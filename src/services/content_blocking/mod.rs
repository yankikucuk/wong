//! Built-in content blocking by category (project decisions 5, 28 and
//! 87; ADR 0004 and ADR 0050).
//!
//! The filter lists ship inside the app (`filter-lists/`, described in
//! `catalog`), so the browser never downloads anything on its own; the
//! user's "Update Lists" button in Settings (`updater`) is the only other
//! way a list changes. Each category the user has on (ads, trackers,
//! cookie notices, …) is converted to WebKit content rules
//! (`filter_converter`) and compiled by WebKit's `WKContentRuleListStore`,
//! which caches the compiled form on disk. Later launches only look the
//! cached lists up, found by a hash of the category's list text and the
//! converter version. A category's exceptions, whole-site ones included,
//! come from its own lists only (ADR 0050, security review H1).
//!
//! One category is one network list and one element hiding list (more
//! when a category is longer than WebKit's limit; see
//! `filter_converter::LayeredRules`). Turning a category on or off only
//! attaches or detaches its lists: nothing else is compiled again.
//!
//! WebKit applies the compiled lists inside the web content process, before
//! a request is sent. It does not report what it blocked, so wong shows
//! whether protection is on, not a count.
//!
//! Protection can be turned off entirely in Settings (decision 28). While
//! it is off nothing is compiled at all; turning it back on loads the
//! categories that are on. Protection can also be turned off per site.
//! Rule lists are attached to or removed from a tab's
//! `WKUserContentController` before each main-frame navigation, depending
//! on the destination site. What a controller has attached is remembered
//! on the controller itself, so a navigation that wants what is already
//! there changes nothing (`configure_for_page`).
//!
//! The "YouTube ads" category (decision 88, ADR 0051) is the exception
//! to "converted from filter lists": its two rule lists are wong's own
//! WebKit JSON (`Category::own_rule_lists`), compiled and attached like
//! the others, and it adds a page script on YouTube pages, attached and
//! removed by the same per-navigation step (`youtube_ads`).
//!
//! No page loads unprotected: while a category that is on has no lists
//! yet, [`state`] is [`ProtectionState::Starting`] and the window holds
//! main-frame loads back; [`preparing_category`] names the category the
//! "Getting protection ready" note waits for. Work on the lists (lookups,
//! conversions, compiles, trying an update) runs as one queue of jobs,
//! one at a time, so only one list is ever in WebKit's compiler.

pub mod catalog;
pub mod filter_converter;
pub mod list_store;
pub mod updater;
pub mod youtube_ads;

use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, VecDeque};
use std::rc::Rc;
use std::time::Instant;

use block2::RcBlock;
use objc2::rc::Retained;
use objc2_foundation::{MainThreadMarker, NSArray, NSError, NSString, NSURL};
use objc2_web_kit::{WKContentRuleList, WKContentRuleListStore, WKUserContentController};

pub use self::catalog::Category;
use self::catalog::{FilterList, ListHeader};
use self::filter_converter::TooManyRules;
use crate::services::settings;

/// Prefix of every rule list identifier wong stores, used to clean up
/// lists compiled from older list versions.
const IDENTIFIER_PREFIX: &str = "wong.";

/// Where protection stands as a whole: what the shield shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProtectionState {
    /// The user turned blocking off in Settings.
    Off,
    /// A category that is on is still being loaded or compiled; page
    /// loads wait.
    Starting,
    /// Every category that is on is loaded (or could not be used while
    /// others are), and attached to every protected page.
    Ready,
    /// No category that is on could be used; pages load unprotected and
    /// the toolbar says so.
    Failed,
}

/// Why a category could not be used.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Unavailable {
    /// Its rules do not fit the lists wong may make of them
    /// (`filter_converter::MAXIMUM_PARTS`).
    TooManyRules(TooManyRules),
    /// WebKit refused to compile them, with WebKit's message.
    Compile(String),
    /// WebKit's rule list store could not be opened.
    NoStore,
}

impl std::fmt::Display for Unavailable {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Unavailable::TooManyRules(too_many) => too_many.fmt(formatter),
            Unavailable::Compile(message) => write!(formatter, "WebKit: {message}"),
            Unavailable::NoStore => formatter.write_str("no rule list store"),
        }
    }
}

/// Where one category stands, for Settings.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CategoryStatus {
    /// Not loaded in this run (it is off, or protection is off).
    NotLoaded,
    /// Being looked up or compiled for the first time; pages wait while
    /// the category is on.
    Preparing,
    /// Loaded; `updating` while a newer version compiles beside it.
    Ready { updating: bool },
    /// Could not be used, and why.
    Unavailable(Unavailable),
}

/// The text a list is used with now: the bundled copy, or a copy the
/// user's update brought (`list_store`).
#[derive(Clone, Debug)]
pub enum ListText {
    /// The copy compiled into the app (`catalog::FilterList::bundled`).
    Bundled(&'static str),
    /// A copy an update brought and WebKit compiled.
    Updated(Rc<str>),
}

impl ListText {
    /// The list's text.
    pub fn as_str(&self) -> &str {
        match self {
            ListText::Bundled(text) => text,
            ListText::Updated(text) => text,
        }
    }
}

/// What wong holds for one category in this run.
#[derive(Default)]
struct CategoryRuntime {
    /// A set of lists is loaded (it may be empty: a category whose rules
    /// all had to be skipped).
    ready: bool,
    /// The loaded lists, in the order they are attached.
    lists: Vec<Retained<WKContentRuleList>>,
    /// The hash the loaded lists were made from.
    hash: Option<u64>,
    /// A job for the category is queued or running.
    busy: bool,
    /// Why the last attempt failed, until one succeeds.
    failure: Option<Unavailable>,
}

/// Work on the lists, done one at a time.
enum Job {
    /// Load (or compile) the category's lists from the current texts,
    /// unless they are loaded already.
    Prepare(Category),
    /// Try new texts for some of a category's lists (an update). They
    /// become the current texts only when WebKit compiled them; `done`
    /// gets the outcome either way.
    Try {
        category: Category,
        texts: Vec<(&'static FilterList, Rc<str>)>,
        done: Box<dyn FnOnce(Result<(), Unavailable>)>,
    },
}

thread_local! {
    static RUNTIME: RefCell<BTreeMap<Category, CategoryRuntime>> = const { RefCell::new(BTreeMap::new()) };
    /// The text each list is used with, by list id; bundled when absent.
    static TEXTS: RefCell<BTreeMap<&'static str, ListText>> = const { RefCell::new(BTreeMap::new()) };
    /// What [`current_hash`] worked out from `TEXTS`; cleared whenever
    /// `TEXTS` changes.
    static CURRENT_HASHES: RefCell<BTreeMap<Category, u64>> = const { RefCell::new(BTreeMap::new()) };
    static QUEUE: RefCell<VecDeque<Job>> = const { RefCell::new(VecDeque::new()) };
    /// A job is running.
    static BUSY: Cell<bool> = const { Cell::new(false) };
    /// Called whenever the queue runs empty, and when the lists to
    /// attach change: releases held page loads and refreshes shields and
    /// Settings.
    static ON_CHANGE: Cell<Option<fn()>> = const { Cell::new(None) };
}

/// Tells the window code that something changed (see [`ON_CHANGE`]).
fn notify() {
    if let Some(on_change) = ON_CHANGE.get() {
        on_change();
    }
}

// MARK: Starting and switching

/// Starts protection at launch: reads updated lists (`list_store`) and,
/// when protection is on, loads every category that is on. `on_change`
/// runs whenever loading settles, and at once when there is nothing to
/// load: a page may already be held back by then (a link that launched
/// wong opens its window before this runs), and with protection off
/// nothing else would ever release it (ADR 0035, F12).
pub fn start(on_change: fn()) {
    ON_CHANGE.set(Some(on_change));
    load_updated_texts();
    if settings::protection_enabled() {
        prepare_enabled_categories();
    }
    if !BUSY.get() {
        notify();
    }
}

/// Reads the copies the user's last updates brought. A copy is used only
/// when it is newer than the bundled one (a later release may bring a
/// newer list than an old update); an older, unreadable or wrong copy is
/// deleted and the bundled one used (security review M2).
fn load_updated_texts() {
    let Some(store) = list_store::ListStore::default_location() else {
        return;
    };
    TEXTS.with_borrow_mut(|texts| {
        texts.clear();
        for list in &catalog::LISTS {
            let text = store.text(list).filter(|text| {
                ListHeader::parse(text).is_newer_than(&ListHeader::parse(list.bundled))
            });
            match text {
                Some(text) => {
                    texts.insert(list.id, ListText::Updated(Rc::from(text)));
                }
                None if store.has_copy(list) => {
                    eprintln!(
                        "wong: content blocking: the bundled {} is newer; the update is removed",
                        list.id
                    );
                    if let Err(error) = store.remove(list) {
                        eprintln!("wong: could not remove the update of {}: {error}", list.id);
                    }
                }
                None => {}
            }
        }
    });
    texts_changed();
}

/// The lists of `category` that use an updated copy now.
fn updated_lists_of(category: Category) -> Vec<&'static FilterList> {
    texts_of(category, &[])
        .into_iter()
        .filter(|(_, text)| matches!(text, ListText::Updated(_)))
        .map(|(list, _)| list)
        .collect()
}

/// Goes back to the bundled copies of `lists` and deletes their stored
/// updates: a category whose updated copy no longer prepares (after a
/// converter or WebKit change) uses the bundled one rather than nothing.
fn fall_back_to_bundled(lists: &[&'static FilterList]) {
    TEXTS.with_borrow_mut(|texts| {
        for list in lists {
            texts.remove(list.id);
        }
    });
    texts_changed();
    if let Some(store) = list_store::ListStore::default_location() {
        for list in lists {
            if let Err(error) = store.remove(list) {
                eprintln!("wong: could not remove the update of {}: {error}", list.id);
            }
        }
    }
}

/// Queues a load of every category that is on and has nothing loaded.
fn prepare_enabled_categories() {
    for category in settings::blocking_categories() {
        let needs_lists = RUNTIME.with_borrow(|runtime| {
            runtime
                .get(&category)
                .is_none_or(|entry| !entry.ready && !entry.busy)
        });
        if needs_lists {
            enqueue(Job::Prepare(category));
        }
    }
}

/// Turns protection on or off everywhere (decision 28) and saves the
/// choice. Turning it on loads the categories that are on, unless they
/// are loaded already.
pub fn set_enabled(enabled: bool) {
    settings::set_protection_enabled(enabled);
    if enabled {
        prepare_enabled_categories();
    }
    if !BUSY.get() {
        notify();
    }
}

/// Turns one category on or off and saves the choice. A category that
/// is loaded is only attached or detached; one turned on for the first
/// time is compiled in the background while pages wait for it.
pub fn set_category_enabled(category: Category, enabled: bool) {
    settings::set_blocking_category(category, enabled);
    if enabled && settings::protection_enabled() {
        prepare_enabled_categories();
    }
    if !BUSY.get() {
        notify();
    }
}

// MARK: Where things stand

/// Where protection stands now. The window code holds page loads back
/// while it is [`ProtectionState::Starting`].
pub fn state() -> ProtectionState {
    let statuses: Vec<CategoryStatus> = settings::blocking_categories()
        .into_iter()
        .map(category_status)
        .collect();
    overall_state(settings::protection_enabled(), &statuses)
}

/// Where `category` stands.
pub fn category_status(category: Category) -> CategoryStatus {
    let queued = QUEUE.with_borrow(|queue| {
        queue.iter().any(|job| match job {
            Job::Prepare(queued) => *queued == category,
            Job::Try { .. } => false,
        })
    });
    RUNTIME.with_borrow(|runtime| {
        let entry = runtime.get(&category);
        let ready = entry.is_some_and(|entry| entry.ready);
        let busy = entry.is_some_and(|entry| entry.busy) || queued;
        if ready {
            CategoryStatus::Ready { updating: busy }
        } else if busy {
            CategoryStatus::Preparing
        } else if let Some(failure) = entry.and_then(|entry| entry.failure.clone()) {
            CategoryStatus::Unavailable(failure)
        } else {
            CategoryStatus::NotLoaded
        }
    })
}

/// The overall state from the protection switch and the status of each
/// category that is on. A category not loaded yet counts as starting: it
/// is about to be, and pages must wait for it.
fn overall_state(protection_enabled: bool, enabled: &[CategoryStatus]) -> ProtectionState {
    if !protection_enabled {
        return ProtectionState::Off;
    }
    let waiting = enabled.iter().any(|status| {
        matches!(
            status,
            CategoryStatus::Preparing | CategoryStatus::NotLoaded
        )
    });
    if waiting {
        return ProtectionState::Starting;
    }
    let all_unavailable = !enabled.is_empty()
        && enabled
            .iter()
            .all(|status| matches!(status, CategoryStatus::Unavailable(_)));
    if all_unavailable {
        ProtectionState::Failed
    } else {
        ProtectionState::Ready
    }
}

/// The categories that are on and whose lists are loaded: what blocks
/// on pages now (the site panel lists them).
pub fn working_categories() -> Vec<Category> {
    settings::blocking_categories()
        .into_iter()
        .filter(|category| is_working(&category_status(*category)))
        .collect()
}

/// Whether a category in `status` blocks on pages now.
fn is_working(status: &CategoryStatus) -> bool {
    matches!(status, CategoryStatus::Ready { .. })
}

/// Whether a category that is on could not be used while protection
/// runs with the others: the shield says so (security review L3).
pub fn some_categories_unavailable() -> bool {
    settings::protection_enabled()
        && settings::blocking_categories()
            .into_iter()
            .any(|category| matches!(category_status(category), CategoryStatus::Unavailable(_)))
}

/// The category that is on and that pages wait for now, if any: what the
/// "Getting protection ready" note names.
pub fn preparing_category() -> Option<Category> {
    if !settings::protection_enabled() {
        return None;
    }
    settings::blocking_categories()
        .into_iter()
        .find(|category| {
            matches!(
                category_status(*category),
                CategoryStatus::Preparing | CategoryStatus::NotLoaded
            )
        })
}

/// The text `list` is used with now.
pub fn current_text(list: &'static FilterList) -> ListText {
    TEXTS
        .with_borrow(|texts| texts.get(list.id).cloned())
        .unwrap_or(ListText::Bundled(list.bundled))
}

// MARK: The job queue

/// Adds `job` to the queue, marking its category busy so pages keep
/// waiting for it, and starts it unless another job runs.
fn enqueue(job: Job) {
    if let Job::Prepare(category) = &job {
        RUNTIME.with_borrow_mut(|runtime| runtime.entry(*category).or_default().busy = true);
    }
    QUEUE.with_borrow_mut(|queue| queue.push_back(job));
    run_next_job();
}

/// Starts the next job unless one runs. When the queue is empty, first
/// queues a load of any category that is on but has neither lists, a job
/// nor a failure (an update of it was refused, or it was turned on while
/// its update ran): pages wait while such a category exists, so it must
/// never be left alone (security review M1). Then removes lists no
/// category uses any more and tells the window code.
fn run_next_job() {
    if BUSY.get() {
        return;
    }
    let Some(job) = QUEUE.with_borrow_mut(VecDeque::pop_front) else {
        if queue_categories_left_without_lists() {
            run_next_job();
            return;
        }
        remove_stale_lists();
        notify();
        return;
    };
    BUSY.set(true);
    match job {
        Job::Prepare(category) => run_prepare(category),
        Job::Try {
            category,
            texts,
            done,
        } => run_try(category, texts, done),
    }
}

/// Queues a load of every category that is on and
/// [`left_without_lists`]; whether there was one.
fn queue_categories_left_without_lists() -> bool {
    if !settings::protection_enabled() {
        return false;
    }
    let left: Vec<Category> = settings::blocking_categories()
        .into_iter()
        .filter(|category| RUNTIME.with_borrow(|runtime| left_without_lists(runtime.get(category))))
        .collect();
    for category in &left {
        RUNTIME.with_borrow_mut(|runtime| runtime.entry(*category).or_default().busy = true);
        QUEUE.with_borrow_mut(|queue| queue.push_back(Job::Prepare(*category)));
    }
    !left.is_empty()
}

/// Whether a category has no lists, no job and no failure: nothing will
/// ever load it unless it is queued. A failed category is not: retrying
/// it by itself would loop; turning it on again retries it.
fn left_without_lists(entry: Option<&CategoryRuntime>) -> bool {
    entry.is_none_or(|entry| !entry.ready && !entry.busy && entry.failure.is_none())
}

/// Ends the running job and starts the next.
fn job_finished() {
    BUSY.set(false);
    run_next_job();
}

/// Runs a [`Job::Prepare`]: nothing when the loaded lists match the
/// current texts; otherwise looks them up or compiles them, and when an
/// updated copy does not prepare, queues the category again with the
/// bundled copies.
fn run_prepare(category: Category) {
    let texts = texts_of(category, &[]);
    let hash = current_hash(category);
    let loaded_hash = RUNTIME.with_borrow(|runtime| {
        runtime
            .get(&category)
            .filter(|entry| entry.ready)
            .and_then(|entry| entry.hash)
    });
    if loaded_hash == Some(hash) {
        mark_idle(category);
        job_finished();
        return;
    }
    Attempt::begin(
        category,
        hash,
        texts,
        Box::new(move |result| {
            match result {
                Ok(lists) => install(category, hash, lists),
                Err(failure) => {
                    eprintln!(
                        "wong: content blocking: {} unavailable: {failure}",
                        category.code()
                    );
                    let updated = updated_lists_of(category);
                    if !updated.is_empty() {
                        // Try again with the bundled copies; the job
                        // queued here keeps pages waiting meanwhile.
                        fall_back_to_bundled(&updated);
                        QUEUE.with_borrow_mut(|queue| queue.push_front(Job::Prepare(category)));
                        job_finished();
                        return;
                    }
                    RUNTIME.with_borrow_mut(|runtime| {
                        let entry = runtime.entry(category).or_default();
                        entry.busy = false;
                        // Lists loaded before (an older version) stay in
                        // use; a first attempt leaves the category out.
                        if !entry.ready {
                            entry.failure = Some(failure);
                        }
                    });
                }
            }
            job_finished();
        }),
    );
}

/// Runs a [`Job::Try`]: compiles the category with `candidates` in place
/// of the current texts, and makes them current only when WebKit
/// compiled them.
fn run_try(
    category: Category,
    candidates: Vec<(&'static FilterList, Rc<str>)>,
    done: Box<dyn FnOnce(Result<(), Unavailable>)>,
) {
    let replaced: Vec<(&'static str, ListText)> = candidates
        .iter()
        .map(|(list, text)| (list.id, ListText::Updated(text.clone())))
        .collect();
    let texts = texts_of(category, &replaced);
    let hash = content_hash(category, &texts);
    RUNTIME.with_borrow_mut(|runtime| runtime.entry(category).or_default().busy = true);
    Attempt::begin(
        category,
        hash,
        texts,
        Box::new(move |result| {
            match result {
                Ok(lists) => {
                    TEXTS.with_borrow_mut(|texts| {
                        for (id, text) in replaced {
                            texts.insert(id, text);
                        }
                    });
                    texts_changed();
                    let was_loaded = RUNTIME
                        .with_borrow(|runtime| runtime.get(&category).is_some_and(|e| e.ready));
                    if was_loaded || settings::blocking_categories().contains(&category) {
                        install(category, hash, lists);
                    } else {
                        // Compiled only to check it; the category is off.
                        mark_idle(category);
                    }
                    done(Ok(()));
                }
                Err(failure) => {
                    mark_idle(category);
                    done(Err(failure));
                }
            }
            job_finished();
        }),
    );
}

/// Makes `lists` the category's loaded lists.
fn install(category: Category, hash: u64, lists: Vec<Retained<WKContentRuleList>>) {
    RUNTIME.with_borrow_mut(|runtime| {
        let entry = runtime.entry(category).or_default();
        entry.ready = true;
        entry.lists = lists;
        entry.hash = Some(hash);
        entry.busy = false;
        entry.failure = None;
    });
}

/// Notes that no job works on `category` any more, leaving its lists
/// (and its failure, if any) as they are.
fn mark_idle(category: Category) {
    RUNTIME.with_borrow_mut(|runtime| runtime.entry(category).or_default().busy = false);
}

/// Queues a reload of every loaded category from the current texts;
/// each keeps its lists until the new ones are ready.
fn refresh_loaded_categories() {
    let loaded: Vec<Category> = RUNTIME.with_borrow(|runtime| {
        runtime
            .iter()
            .filter(|(_, entry)| entry.ready)
            .map(|(category, _)| *category)
            .collect()
    });
    for category in loaded {
        QUEUE.with_borrow_mut(|queue| queue.push_back(Job::Prepare(category)));
        RUNTIME.with_borrow_mut(|runtime| runtime.entry(category).or_default().busy = true);
    }
}

/// Queues an update attempt (see [`Job::Try`]); used by `updater`.
pub(crate) fn try_texts(
    category: Category,
    texts: Vec<(&'static FilterList, Rc<str>)>,
    done: impl FnOnce(Result<(), Unavailable>) + 'static,
) {
    enqueue(Job::Try {
        category,
        texts,
        done: Box::new(done),
    });
}

/// Goes back to the bundled copy of every list ("Use Bundled Lists"):
/// forgets the updated texts and reloads every loaded category, each
/// keeping its lists until the bundled ones are ready.
pub(crate) fn use_bundled_texts() {
    TEXTS.with_borrow_mut(BTreeMap::clear);
    texts_changed();
    refresh_loaded_categories();
    run_next_job();
}

/// The texts of `category`'s lists, with `replaced` (list id, text)
/// taking the place of the current ones.
fn texts_of(
    category: Category,
    replaced: &[(&'static str, ListText)],
) -> Vec<(&'static FilterList, ListText)> {
    category
        .lists()
        .into_iter()
        .map(|list| {
            let text = replaced
                .iter()
                .find(|(id, _)| *id == list.id)
                .map(|(_, text)| text.clone())
                .unwrap_or_else(|| current_text(list));
            (list, text)
        })
        .collect()
}

/// The hash of `category`'s lists as they are used now (see
/// [`content_hash`]), worked out once per change of the texts.
fn current_hash(category: Category) -> u64 {
    if let Some(hash) = CURRENT_HASHES.with_borrow(|hashes| hashes.get(&category).copied()) {
        return hash;
    }
    let hash = content_hash(category, &texts_of(category, &[]));
    CURRENT_HASHES.with_borrow_mut(|hashes| hashes.insert(category, hash));
    hash
}

/// Forgets what was worked out from the texts, after they changed.
fn texts_changed() {
    CURRENT_HASHES.with_borrow_mut(BTreeMap::clear);
}

// MARK: Loading or compiling one category

/// Callback of an [`Attempt`]: the lists in order, or why there are none.
type AttemptDone = Box<dyn FnOnce(Result<Vec<Retained<WKContentRuleList>>, Unavailable>)>;

/// One load-or-compile of a category's lists from given texts, shared by
/// WebKit's asynchronous callbacks.
struct Attempt {
    category: Category,
    hash: u64,
    store: Retained<WKContentRuleListStore>,
    texts: RefCell<Vec<(&'static FilterList, ListText)>>,
    /// The lists found or compiled, by position.
    lists: RefCell<Vec<Option<Retained<WKContentRuleList>>>>,
    /// Lookups not answered yet.
    lookups_pending: Cell<usize>,
    /// JSON texts not yet handed to WebKit, with their position. Each
    /// text leaves here, and is dropped, when its compile starts.
    waiting: RefCell<VecDeque<(usize, String)>>,
    /// Identifiers this attempt compiled, removed again if it fails.
    compiled: RefCell<Vec<String>>,
    failure: RefCell<Option<Unavailable>>,
    done: RefCell<Option<AttemptDone>>,
    /// When the attempt began, for the log line that says how long a
    /// category took.
    started: Instant,
}

impl Attempt {
    /// Looks up a complete set of lists for `hash` in WebKit's store;
    /// compiles them when there is none.
    fn begin(
        category: Category,
        hash: u64,
        texts: Vec<(&'static FilterList, ListText)>,
        done: AttemptDone,
    ) {
        let Some(store) = rule_list_store() else {
            done(Err(Unavailable::NoStore));
            return;
        };
        let attempt = Rc::new(Attempt {
            category,
            hash,
            store,
            texts: RefCell::new(texts),
            lists: RefCell::new(Vec::new()),
            lookups_pending: Cell::new(0),
            waiting: RefCell::new(VecDeque::new()),
            compiled: RefCell::new(Vec::new()),
            failure: RefCell::new(None),
            done: RefCell::new(Some(done)),
            started: Instant::now(),
        });
        let listed_attempt = attempt.clone();
        let listed = RcBlock::new(move |identifiers: *mut NSArray<NSString>| {
            // SAFETY: WebKit passes a valid array or null.
            let names: Vec<String> = unsafe { Retained::retain(identifiers) }
                .map(|identifiers| identifiers.iter().map(|name| name.to_string()).collect())
                .unwrap_or_default();
            let prefix = identifier_prefix(listed_attempt.category, listed_attempt.hash);
            match complete_set(&names, &prefix) {
                Some(total) => listed_attempt.look_up(total),
                None => listed_attempt.compile(),
            }
        });
        unsafe {
            attempt
                .store
                .getAvailableContentRuleListIdentifiers(Some(&listed))
        };
    }

    /// Looks up the `total` stored lists of this hash.
    fn look_up(self: &Rc<Self>, total: usize) {
        *self.lists.borrow_mut() = vec![None; total];
        self.lookups_pending.set(total);
        for index in 0..total {
            let identifier =
                NSString::from_str(&identifier(self.category, self.hash, index, total));
            let answered = self.clone();
            let looked_up = RcBlock::new(move |list: *mut WKContentRuleList, _: *mut NSError| {
                // SAFETY: WebKit passes a valid list or null.
                answered.lists.borrow_mut()[index] = unsafe { Retained::retain(list) };
                let pending = answered.lookups_pending.get() - 1;
                answered.lookups_pending.set(pending);
                if pending > 0 {
                    return;
                }
                let complete = answered.lists.borrow().iter().all(Option::is_some);
                if complete {
                    answered.finish();
                } else {
                    answered.compile();
                }
            });
            unsafe {
                self.store
                    .lookUpContentRuleListForIdentifier_completionHandler(
                        Some(&identifier),
                        Some(&looked_up),
                    )
            };
        }
    }

    /// Converts the texts and hands the lists to WebKit one at a time.
    ///
    /// What is alive afterwards is the JSON text alone (about 7 MB for
    /// the largest category): the converter writes each rule into its
    /// list's text as it goes (`filter_converter::RuleList`).
    fn compile(self: &Rc<Self>) {
        let own = self.category.own_rule_lists();
        if !own.is_empty() {
            // wong's own lists are WebKit rules already (ADR 0051).
            let json: Vec<String> = own.iter().map(|list| list.to_string()).collect();
            self.compile_all(json);
            return;
        }
        let texts = std::mem::take(&mut *self.texts.borrow_mut());
        let sources: Vec<&str> = texts.iter().map(|(_, text)| text.as_str()).collect();
        let rules = filter_converter::convert(&sources);
        drop(sources);
        drop(texts);
        eprintln!(
            "wong: converted {}: {} network rules, {} element hiding rules, {} filters skipped",
            self.category.code(),
            rules.network.len(),
            rules.cosmetic.len(),
            rules.skipped,
        );
        let limit = filter_converter::WEBKIT_RULE_LIMIT;
        let filter_converter::ConvertedRules {
            network, cosmetic, ..
        } = rules;
        let json = network.into_webkit_lists(limit).and_then(|mut network| {
            network.extend(cosmetic.into_webkit_lists(limit)?);
            Ok(network)
        });
        match json {
            Ok(json) => self.compile_all(json),
            Err(too_many) => {
                *self.failure.borrow_mut() = Some(Unavailable::TooManyRules(too_many));
                self.finish();
            }
        }
    }

    /// Hands `json`, the category's lists in order, to WebKit one at a
    /// time.
    fn compile_all(self: &Rc<Self>, json: Vec<String>) {
        *self.lists.borrow_mut() = vec![None; json.len()];
        let total = json.len();
        *self.waiting.borrow_mut() = json.into_iter().enumerate().collect();
        if total == 0 {
            self.finish();
            return;
        }
        self.compile_next(total);
    }

    /// Hands the next waiting list to WebKit; the following one starts
    /// when this one is done.
    fn compile_next(self: &Rc<Self>, total: usize) {
        let Some((index, text)) = self.waiting.borrow_mut().pop_front() else {
            self.finish();
            return;
        };
        let name = identifier(self.category, self.hash, index, total);
        let identifier = NSString::from_str(&name);
        let encoded = NSString::from_str(&text);
        // WebKit has its own copy from here on.
        drop(text);
        let compiled = self.clone();
        let done = RcBlock::new(move |list: *mut WKContentRuleList, error: *mut NSError| {
            // SAFETY: WebKit passes a valid list or error, or null.
            let list = unsafe { Retained::retain(list) };
            let error = unsafe { Retained::retain(error) }
                .map(|error| error.localizedDescription().to_string());
            match list {
                Some(list) => {
                    compiled.lists.borrow_mut()[index] = Some(list);
                    compiled.compiled.borrow_mut().push(name.clone());
                    compiled.compile_next(total);
                }
                None => {
                    *compiled.failure.borrow_mut() =
                        Some(Unavailable::Compile(error.unwrap_or_default()));
                    compiled.waiting.borrow_mut().clear();
                    compiled.finish();
                }
            }
        });
        unsafe {
            self.store
                .compileContentRuleListForIdentifier_encodedContentRuleList_completionHandler(
                    Some(&identifier),
                    Some(&encoded),
                    Some(&done),
                );
        }
    }

    /// Hands the result to the job. A failed attempt removes what it
    /// compiled, so a half-compiled set is never found later.
    fn finish(self: &Rc<Self>) {
        let Some(done) = self.done.borrow_mut().take() else {
            return;
        };
        if let Some(failure) = self.failure.borrow_mut().take() {
            for name in self.compiled.borrow_mut().drain(..) {
                remove_list(&self.store, &name);
            }
            done(Err(failure));
            return;
        }
        let lists: Vec<Retained<WKContentRuleList>> =
            self.lists.borrow_mut().drain(..).flatten().collect();
        eprintln!(
            "wong: content blocking: {} ready, {} lists {} in {} ms",
            self.category.code(),
            lists.len(),
            if self.compiled.borrow().is_empty() {
                "found"
            } else {
                "compiled"
            },
            self.started.elapsed().as_millis()
        );
        done(Ok(lists));
    }
}

/// WebKit's default rule list store.
fn rule_list_store() -> Option<Retained<WKContentRuleListStore>> {
    let mtm = MainThreadMarker::new()?;
    unsafe { WKContentRuleListStore::defaultStore(mtm) }
}

/// Asks WebKit to delete the compiled list `name`; nothing waits for it.
fn remove_list(store: &WKContentRuleListStore, name: &str) {
    let ignore = RcBlock::new(|_error: *mut NSError| {});
    unsafe {
        store.removeContentRuleListForIdentifier_completionHandler(
            Some(&NSString::from_str(name)),
            Some(&ignore),
        );
    }
}

/// Deletes compiled lists no category's current texts would use: older
/// list versions, older converters, and attempts that lost. A category
/// that is off keeps its current lists, so turning it on again is quick.
fn remove_stale_lists() {
    let Some(store) = rule_list_store() else {
        return;
    };
    let current: Vec<String> = Category::ALL
        .into_iter()
        .map(|category| identifier_prefix(category, current_hash(category)))
        .collect();
    let store_for_removal = store.clone();
    let listed = RcBlock::new(move |identifiers: *mut NSArray<NSString>| {
        // SAFETY: WebKit passes a valid array or null.
        let Some(identifiers) = (unsafe { Retained::retain(identifiers) }) else {
            return;
        };
        for identifier in identifiers.iter() {
            let name = identifier.to_string();
            if is_stale(&name, &current) {
                remove_list(&store_for_removal, &name);
            }
        }
    });
    unsafe { store.getAvailableContentRuleListIdentifiers(Some(&listed)) };
}

/// Whether the stored list `name` is wong's and none of the `current`
/// identifier prefixes.
fn is_stale(name: &str, current: &[String]) -> bool {
    name.starts_with(IDENTIFIER_PREFIX) && !current.iter().any(|prefix| name.starts_with(prefix))
}

// MARK: Identifiers

/// `wong.<category>.<hash>.`: the start of every list identifier of one
/// version of a category.
fn identifier_prefix(category: Category, hash: u64) -> String {
    format!("{IDENTIFIER_PREFIX}{}.{hash:016x}.", category.code())
}

/// `wong.<category>.<hash>.<index>-<total>`: one list of a category's
/// set. The total in every name tells whether a stored set is complete
/// (a compile cut short leaves an incomplete one).
fn identifier(category: Category, hash: u64, index: usize, total: usize) -> String {
    format!("{}{index}-{total}", identifier_prefix(category, hash))
}

/// The size of the complete set of lists starting with `prefix` among
/// `names`, or `None` when there is no complete set.
fn complete_set(names: &[String], prefix: &str) -> Option<usize> {
    let parts: Vec<(usize, usize)> = names
        .iter()
        .filter_map(|name| name.strip_prefix(prefix))
        .filter_map(|rest| {
            let (index, total) = rest.split_once('-')?;
            Some((index.parse().ok()?, total.parse().ok()?))
        })
        .collect();
    let total = parts.first()?.1;
    let complete = total > 0
        && parts.iter().all(|(_, other)| *other == total)
        && (0..total).all(|index| parts.iter().any(|(found, _)| *found == index));
    complete.then_some(total)
}

/// FNV-1a over the category's list texts, its own rule lists (ADR 0051)
/// and the converter version. Stable across Rust versions, unlike
/// `DefaultHasher`, so cached lists survive toolchain updates.
fn content_hash(category: Category, texts: &[(&'static FilterList, ListText)]) -> u64 {
    const OFFSET_BASIS: u64 = 0xcbf2_9ce4_8422_2325;
    const PRIME: u64 = 0x0000_0100_0000_01b3;
    let add = |hash: u64, bytes: &[u8]| {
        bytes.iter().fold(hash, |hash, byte| {
            (hash ^ u64::from(*byte)).wrapping_mul(PRIME)
        })
    };
    let mut hash = add(OFFSET_BASIS, category.code().as_bytes());
    for (list, text) in texts {
        hash = add(hash, list.id.as_bytes());
        hash = add(hash, &[0]);
        hash = add(hash, text.as_str().as_bytes());
        hash = add(hash, &[0]);
    }
    for own in category.own_rule_lists() {
        hash = add(hash, own.as_bytes());
        hash = add(hash, &[0]);
    }
    add(hash, &filter_converter::CONVERTER_VERSION.to_le_bytes())
}

// MARK: Attaching to pages

/// Attaches or removes the rule lists on a tab's content controller for a
/// navigation to `url` (`None` for a tab with no page yet). Call before
/// the main frame loads, and after the lists in use change.
///
/// Only web pages (`http`, `https`) and local files, which may load from
/// the web, get lists. wong's own pages (`wong://`) and extension pages
/// never do: filter lists
/// are written for websites, and a list could hide or block part of a
/// page wong itself shows (security review, "wong's own pages").
///
/// Only the difference is applied: lists the controller has and still
/// wants stay attached, others are removed or added one by one. Taking
/// every list off and putting them back (on each main-frame decision,
/// ADR 0035 F05, and on each category switch or update, security review
/// M3) took the element hiding away from a page that stays. With
/// protection off, in Settings or for the site, every list goes.
///
/// The same step attaches or removes the "YouTube ads" page script
/// (`youtube_ads::script_applies`, ADR 0051), after the lists, so it
/// follows every switch and every navigation exactly like them. Returns
/// whether the script was attached or removed: a YouTube page already
/// shown then runs without what it now should have, and the caller of a
/// switch reloads it (review L1).
pub fn configure_for_page(
    controller: &WKUserContentController,
    url: Option<&NSURL>,
    source: PageSource,
) -> ScriptChange {
    let scheme = url
        .and_then(|url| url.scheme())
        .map(|scheme| scheme.to_string().to_ascii_lowercase());
    let host = url.and_then(|url| url.host()).map(|host| host.to_string());
    let site_switched_off = host
        .as_deref()
        .is_some_and(|host| settings::is_protection_disabled_for(&site_key(host)));
    let disabled_for_site = !scheme_takes_lists(scheme.as_deref()) || site_switched_off;
    attach_lists(controller, disabled_for_site);
    let wants_script = youtube_ads::script_applies(youtube_ads::ScriptConditions {
        category_on: settings::blocking_categories().contains(&Category::YouTubeAds),
        lists_ready: is_working(&category_status(Category::YouTubeAds)),
        protection_on: settings::protection_enabled(),
        site_switched_off,
        generated_page: source == PageSource::Generated,
        scheme: scheme.as_deref(),
        host: host.as_deref(),
    });
    if youtube_ads::configure_script(controller, wants_script) {
        ScriptChange::Changed
    } else {
        ScriptChange::Unchanged
    }
}

/// Whether [`configure_for_page`] attached or removed the YouTube script.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ScriptChange {
    /// The controller already had the script exactly when it should.
    Unchanged,
    /// The script was attached or removed: a page already shown runs
    /// without what it now should have until it is reloaded.
    Changed,
}

/// The list part of [`configure_for_page`]: the lists in use, or none
/// when protection is off or `disabled_for_site`.
fn attach_lists(controller: &WKUserContentController, disabled_for_site: bool) {
    let wanted: Vec<Retained<WKContentRuleList>> = if lists_apply(state(), disabled_for_site) {
        lists_in_use()
    } else {
        Vec::new()
    };
    let attached = attached_lists(controller);
    let identifiers = |lists: &[Retained<WKContentRuleList>]| -> Vec<String> {
        lists
            .iter()
            .map(|list| unsafe { list.identifier() }.to_string())
            .collect()
    };
    let Some(attached) = attached else {
        // A controller seen for the first time may carry lists from its
        // configuration; it starts clean.
        unsafe { controller.removeAllContentRuleLists() };
        for list in &wanted {
            unsafe { controller.addContentRuleList(list) };
        }
        remember_attached_lists(controller, &wanted);
        return;
    };
    let (remove, add) = attachment_changes(&identifiers(&attached), &identifiers(&wanted));
    if remove.is_empty() && add.is_empty() {
        return;
    }
    for index in remove {
        unsafe { controller.removeContentRuleList(&attached[index]) };
    }
    for index in add {
        unsafe { controller.addContentRuleList(&wanted[index]) };
    }
    remember_attached_lists(controller, &wanted);
}

/// Where the page a content controller is configured for comes from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PageSource {
    /// Loaded from its address (or no page yet).
    Site,
    /// HTML wong generated with the site's address as its base: an error
    /// page or the reader view. It gets the lists as before, but never
    /// the "YouTube ads" script (ADR 0051, review L2).
    Generated,
}

/// The loaded lists of every category that is on.
fn lists_in_use() -> Vec<Retained<WKContentRuleList>> {
    let enabled = settings::blocking_categories();
    RUNTIME.with_borrow(|runtime| {
        enabled
            .iter()
            .filter_map(|category| runtime.get(category).filter(|entry| entry.ready))
            .flat_map(|entry| entry.lists.iter().cloned())
            .collect()
    })
}

/// Whether a page with this scheme may get lists: web pages, local
/// files, and a tab with no page yet (its first page is configured when
/// it loads).
fn scheme_takes_lists(scheme: Option<&str>) -> bool {
    matches!(scheme, None | Some("http" | "https" | "file"))
}

/// Whether a page gets any list: not while protection is off in
/// Settings or for its site.
fn lists_apply(state: ProtectionState, disabled_for_site: bool) -> bool {
    state != ProtectionState::Off && !disabled_for_site
}

/// Which attached lists to remove and which wanted lists to add, as
/// positions in `attached` and `wanted` (both by identifier). Lists in
/// both stay as they are.
fn attachment_changes(attached: &[String], wanted: &[String]) -> (Vec<usize>, Vec<usize>) {
    let remove = attached
        .iter()
        .enumerate()
        .filter(|(_, identifier)| !wanted.contains(identifier))
        .map(|(index, _)| index)
        .collect();
    let add = wanted
        .iter()
        .enumerate()
        .filter(|(_, identifier)| !attached.contains(identifier))
        .map(|(index, _)| index)
        .collect();
    (remove, add)
}

/// The lists `configure_for_page` last attached to `controller`; `None`
/// for a controller it has not seen. They live on the controller (an
/// associated array, which also keeps them alive for removing later), so
/// they cannot outlive it or be mistaken for another controller's, as an
/// entry in a map keyed by address could.
fn attached_lists(
    controller: &WKUserContentController,
) -> Option<Vec<Retained<WKContentRuleList>>> {
    let object: *const WKUserContentController = controller;
    // SAFETY: `controller` is a live object; the key is a static's
    // address; only `remember_attached_lists` stores under it, and it
    // stores an `NSArray` of rule lists.
    let array = unsafe {
        objc2::ffi::objc_getAssociatedObject(object.cast(), attached_lists_key())
            .cast::<NSArray<WKContentRuleList>>()
            .as_ref()
    };
    array.map(|array| array.to_vec())
}

/// Records on `controller` the lists now attached to it, read back by
/// [`attached_lists`].
fn remember_attached_lists(
    controller: &WKUserContentController,
    lists: &[Retained<WKContentRuleList>],
) {
    let object: *const WKUserContentController = controller;
    let array = NSArray::from_retained_slice(lists);
    // SAFETY: as in `attached_lists`; the controller retains the array
    // and releases it with itself.
    unsafe {
        objc2::ffi::objc_setAssociatedObject(
            object.cast_mut().cast(),
            attached_lists_key(),
            Retained::as_ptr(&array).cast_mut().cast(),
            objc2::ffi::OBJC_ASSOCIATION_RETAIN_NONATOMIC,
        );
    }
}

/// The key of the associated array that holds, on a content controller,
/// the lists attached to it. Only its address is used.
static ATTACHED_LISTS_KEY: u8 = 0;

/// The address of [`ATTACHED_LISTS_KEY`], as the runtime takes it.
fn attached_lists_key() -> *const std::ffi::c_void {
    let key: *const u8 = &ATTACHED_LISTS_KEY;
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_web_pages_take_lists() {
        assert!(scheme_takes_lists(Some("https")));
        assert!(scheme_takes_lists(Some("http")));
        assert!(scheme_takes_lists(Some("file")));
        assert!(scheme_takes_lists(None));
        for own in ["wong", "webkit-extension", "about", "data"] {
            assert!(!scheme_takes_lists(Some(own)), "{own}");
        }
    }

    #[test]
    fn lists_apply_unless_protection_is_off_anywhere() {
        for state in [
            ProtectionState::Ready,
            ProtectionState::Starting,
            ProtectionState::Failed,
        ] {
            assert!(lists_apply(state, false));
            assert!(!lists_apply(state, true));
        }
        assert!(!lists_apply(ProtectionState::Off, false));
    }

    /// Security review M3: switching a category or updating one changes
    /// only its own lists on an open page; the others stay attached, so
    /// their element hiding stays on the page.
    #[test]
    fn only_changed_lists_are_attached_or_removed() {
        let names = |list: &[&str]| -> Vec<String> { list.iter().map(|n| n.to_string()).collect() };
        let ads = ["wong.ads.1.0-2", "wong.ads.1.1-2"];
        let cookies = ["wong.cookies.5.0-2", "wong.cookies.5.1-2"];
        // Cookie notices turned on: two lists added, none removed.
        let attached = names(&ads);
        let wanted = names(&[ads[0], ads[1], cookies[0], cookies[1]]);
        assert_eq!(attachment_changes(&attached, &wanted), (vec![], vec![2, 3]));
        // Turned off again.
        assert_eq!(attachment_changes(&wanted, &attached), (vec![2, 3], vec![]));
        // Ads updated: its old lists go, its new ones come, cookies stay.
        let updated = names(&["wong.ads.2.0-2", "wong.ads.2.1-2", cookies[0], cookies[1]]);
        assert_eq!(
            attachment_changes(&wanted, &updated),
            (vec![0, 1], vec![0, 1])
        );
        // Nothing changed: nothing touched.
        assert_eq!(attachment_changes(&wanted, &wanted), (vec![], vec![]));
    }

    #[test]
    fn site_keys_ignore_www_and_case() {
        assert_eq!(site_key("www.Example.com"), "example.com");
        assert_eq!(site_key("news.example.com."), "news.example.com");
    }

    #[test]
    fn pages_wait_for_every_category_that_is_on() {
        use CategoryStatus::*;
        let ready = Ready { updating: false };
        let broken = Unavailable(super::Unavailable::NoStore);
        assert_eq!(overall_state(false, &[Preparing]), ProtectionState::Off);
        assert_eq!(
            overall_state(true, &[ready.clone(), Preparing]),
            ProtectionState::Starting
        );
        assert_eq!(overall_state(true, &[NotLoaded]), ProtectionState::Starting);
        // An update compiling beside loaded lists holds nothing back.
        assert_eq!(
            overall_state(true, &[Ready { updating: true }]),
            ProtectionState::Ready
        );
        // One category that failed leaves the others working.
        assert_eq!(
            overall_state(true, &[ready.clone(), broken.clone()]),
            ProtectionState::Ready
        );
        assert_eq!(overall_state(true, &[broken]), ProtectionState::Failed);
        // Protection on with every category off blocks nothing, and
        // nothing is waited for.
        assert_eq!(overall_state(true, &[]), ProtectionState::Ready);
    }

    /// Security review M1: an update of a category that is on but not
    /// loaded yet was refused, which left it with no lists, no job and no
    /// failure, and pages waited for it until wong quit. Such a category
    /// is queued again when the queue runs empty.
    #[test]
    fn a_category_left_without_lists_is_loaded_again() {
        assert!(left_without_lists(None));
        let refused_update = CategoryRuntime::default();
        assert!(left_without_lists(Some(&refused_update)));
        let loaded = CategoryRuntime {
            ready: true,
            ..CategoryRuntime::default()
        };
        assert!(!left_without_lists(Some(&loaded)));
        let queued = CategoryRuntime {
            busy: true,
            ..CategoryRuntime::default()
        };
        assert!(!left_without_lists(Some(&queued)));
        let failed = CategoryRuntime {
            failure: Some(Unavailable::NoStore),
            ..CategoryRuntime::default()
        };
        assert!(!left_without_lists(Some(&failed)));
        // While it is left, pages wait; once failed, they no longer do.
        assert_eq!(
            overall_state(true, &[CategoryStatus::NotLoaded]),
            ProtectionState::Starting
        );
        assert_eq!(
            overall_state(true, &[CategoryStatus::Unavailable(Unavailable::NoStore)]),
            ProtectionState::Failed
        );
    }

    /// Security review L3: the site panel names only categories that
    /// block, not ones still preparing or that failed.
    #[test]
    fn only_loaded_categories_count_as_working() {
        assert!(is_working(&CategoryStatus::Ready { updating: false }));
        assert!(is_working(&CategoryStatus::Ready { updating: true }));
        assert!(!is_working(&CategoryStatus::Preparing));
        assert!(!is_working(&CategoryStatus::NotLoaded));
        assert!(!is_working(&CategoryStatus::Unavailable(
            Unavailable::NoStore
        )));
    }

    #[test]
    fn a_stored_set_is_used_only_when_complete() {
        let prefix = identifier_prefix(Category::Ads, 0xab);
        let name = |index, total| identifier(Category::Ads, 0xab, index, total);
        assert_eq!(prefix, "wong.ads.00000000000000ab.");
        assert_eq!(name(1, 2), "wong.ads.00000000000000ab.1-2");
        let names = vec![name(0, 2), name(1, 2), "wong.trackers.x.0-1".to_string()];
        assert_eq!(complete_set(&names, &prefix), Some(2));
        assert_eq!(complete_set(&[name(0, 2)], &prefix), None);
        assert_eq!(complete_set(&[name(0, 2), name(1, 3)], &prefix), None);
        assert_eq!(complete_set(&[], &prefix), None);
    }

    #[test]
    fn stale_lists_are_wong_lists_of_no_current_version() {
        let current = vec![identifier_prefix(Category::Ads, 1)];
        assert!(!is_stale("wong.ads.0000000000000001.0-2", &current));
        assert!(is_stale("wong.ads.0000000000000002.0-2", &current));
        // The single pair of lists from before categories.
        assert!(is_stale("wong.network.00000000000000ff", &current));
        assert!(!is_stale("someone.else", &current));
    }

    /// wong's own rule lists are part of the hash, so a release that
    /// changes them compiles them again.
    #[test]
    fn the_hash_of_own_rule_lists_is_stable_and_their_own() {
        let youtube = content_hash(Category::YouTubeAds, &[]);
        assert_eq!(youtube, content_hash(Category::YouTubeAds, &[]));
        assert_ne!(youtube, content_hash(Category::Ads, &[]));
        assert!(Category::YouTubeAds.lists().is_empty());
        assert!(texts_of(Category::YouTubeAds, &[]).is_empty());
    }

    #[test]
    fn the_hash_follows_texts_and_category() {
        let list = &catalog::LISTS[0];
        let text = |content: &str| vec![(list, ListText::Updated(Rc::from(content)))];
        let base = content_hash(Category::Ads, &text("a"));
        assert_ne!(base, content_hash(Category::Ads, &text("b")));
        assert_ne!(base, content_hash(Category::Trackers, &text("a")));
        assert_eq!(base, content_hash(Category::Ads, &text("a")));
    }
}
