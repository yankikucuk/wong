//! The user's "Update Lists" button in Settings > Privacy (project
//! decision 87/7B, ADR 0050). Nothing here ever runs by itself: an update
//! starts only from that button, and decision 5 ("no update pings")
//! holds for everything else.
//!
//! The requests go through `own_requests`: https only, no cookies, no
//! cache (so no `If-None-Match` or `If-Modified-Since`), the plain
//! User-Agent "wong", a fixed `Accept-Language: en` instead of the
//! interface languages, and redirects followed only to https on the same host and port.
//! Each list is fetched from the one address `catalog` names for it.
//! A server learns the Mac's IP address and the time; Settings says so
//! next to the button.
//!
//! A downloaded copy replaces the list in use only when it passes every
//! check, in this order ([`check_download`], then the category's
//! conversion and WebKit's compile in `content_blocking::try_texts`):
//!
//! 1. the body is at most three times the bundled copy, and never more
//!    than 20 MB (the download stops there);
//! 2. it is UTF-8 text whose header is a filter list's (`[Adblock Plus`
//!    or `!`) naming the expected list (`! Title:`);
//! 3. it has within ±50% of the bundled copy's filters, and at most
//!    [`MAXIMUM_NEW_WHOLE_SITE_EXCEPTIONS`] whole-site exceptions the
//!    bundled copy does not have;
//! 4. it converts within the rule limit (split or refused,
//!    `filter_converter::LayeredRules`);
//! 5. WebKit compiles the result.
//!
//! On any failure the previous copy (an earlier update, or the bundled
//! one) stays in use and Settings says which list failed and why
//! (`list_store::Refusal`).

use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::rc::Rc;
use std::time::{SystemTime, UNIX_EPOCH};

use super::catalog::{self, Category, FilterList, ListHeader};
use super::filter_converter;
use super::list_store::{ListStore, Refusal, UpdateResult};
use super::{ListText, Unavailable};
use crate::services::own_requests::{self, Failure, Request, RequestHandle};
use crate::services::settings;

/// A downloaded copy may be this many times the bundled copy's size.
pub const SIZE_FACTOR: usize = 3;
/// A downloaded copy is never larger than this (bytes).
pub const SIZE_CEILING: usize = 20 * 1024 * 1024;
/// A downloaded copy may add at most this many whole-site exceptions
/// (`@@||site^$document`, `$elemhide`) to the bundled copy's. Each turns
/// the category off on a site; EasyList has one today, so dozens of new
/// ones mean something other than routine maintenance (security review
/// H1).
pub const MAXIMUM_NEW_WHOLE_SITE_EXCEPTIONS: usize = 20;

/// Which lists an update fetches.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Scope {
    /// The lists of the categories that are on (the button's default).
    CategoriesInUse,
    /// Every bundled list ("Update All Lists").
    AllLists,
}

thread_local! {
    /// An update is running.
    static RUNNING: Cell<bool> = const { Cell::new(false) };
    /// The download in flight, while the lists are being fetched; the
    /// Cancel button stops it.
    static DOWNLOAD: Cell<Option<RequestHandle>> = const { Cell::new(None) };
    /// The user cancelled the running update.
    static CANCELLED: Cell<bool> = const { Cell::new(false) };
}

/// Whether an update is running now.
pub fn is_running() -> bool {
    RUNNING.get()
}

/// Whether the running update can still be cancelled: while lists are
/// downloaded. Once every list is in, the checked copies are compiled,
/// which WebKit cannot stop; that takes seconds.
pub fn can_cancel() -> bool {
    RUNNING.get() && !CANCELLED.get() && DOWNLOAD.get().is_some()
}

/// Cancels the running update (security review L1): the download in
/// flight stops, nothing more is fetched or tried, and every list keeps
/// the copy it had.
pub fn cancel() {
    if !can_cancel() {
        return;
    }
    CANCELLED.set(true);
    if let Some(handle) = DOWNLOAD.take() {
        own_requests::cancel(handle);
    }
}

/// The largest copy of `list` an update accepts (bytes).
pub fn size_cap(list: &FilterList) -> usize {
    (list.bundled.len() * SIZE_FACTOR).min(SIZE_CEILING)
}

/// What a downloaded copy turned out to be.
#[derive(Debug, PartialEq, Eq)]
pub enum Checked {
    /// The copy wong uses already.
    Unchanged,
    /// A new copy that passed the checks on its own; conversion and
    /// compiling come next.
    Candidate(String),
}

/// Checks 1 to 3 of the module documentation for a downloaded `body` of
/// `list`, given the text wong uses now.
pub fn check_download(list: &FilterList, current: &str, body: Vec<u8>) -> Result<Checked, Refusal> {
    let cap = size_cap(list);
    if body.len() > cap {
        return Err(Refusal::TooLarge { limit: cap as u64 });
    }
    let Ok(text) = String::from_utf8(body) else {
        return Err(Refusal::NotText);
    };
    let text = match text.strip_prefix('\u{feff}') {
        Some(rest) => rest.to_string(),
        None => text,
    };
    let first_line = text.lines().map(str::trim).find(|line| !line.is_empty());
    let looks_like_a_list =
        first_line.is_some_and(|line| line.starts_with("[Adblock Plus") || line.starts_with('!'));
    let title = ListHeader::parse(&text).title;
    if !looks_like_a_list || title.as_deref() != Some(list.title) {
        return Err(Refusal::WrongHeader { title });
    }
    let bundled = catalog::filter_count(list.bundled);
    let found = catalog::filter_count(&text);
    if !filter_count_is_plausible(found, bundled) {
        return Err(Refusal::FilterCount {
            found: found as u64,
            bundled: bundled as u64,
        });
    }
    let added = new_whole_site_exceptions(list.bundled, &text);
    if added > MAXIMUM_NEW_WHOLE_SITE_EXCEPTIONS {
        return Err(Refusal::WholeSiteExceptions {
            added: added as u64,
        });
    }
    if text == current {
        return Ok(Checked::Unchanged);
    }
    Ok(Checked::Candidate(text))
}

/// How many whole-site exceptions `candidate` has that `bundled` has not.
fn new_whole_site_exceptions(bundled: &str, candidate: &str) -> usize {
    let known = filter_converter::whole_site_exceptions(bundled);
    filter_converter::whole_site_exceptions(candidate)
        .iter()
        .filter(|site| known.binary_search(site).is_err())
        .count()
}

/// Whether `found` filters is within ±50% of the bundled copy's.
fn filter_count_is_plausible(found: usize, bundled: usize) -> bool {
    found * 2 >= bundled && found * 2 <= bundled * 3
}

/// The refusal for a category that could not take its new texts.
fn refusal_for(unavailable: &Unavailable) -> Refusal {
    match unavailable {
        Unavailable::TooManyRules(too_many) => Refusal::TooManyRules {
            rules: too_many.rules as u64,
        },
        Unavailable::Compile(message) => Refusal::Compile {
            message: message.clone(),
        },
        Unavailable::NoStore => Refusal::Compile {
            message: unavailable.to_string(),
        },
    }
}

/// How a compiled copy's update ended, given whether writing it to disk
/// worked (security review L4: a copy that could not be kept was
/// reported as updated).
fn kept_result(stored: std::io::Result<()>) -> UpdateResult {
    match stored {
        Ok(()) => UpdateResult::Updated,
        Err(error) => {
            eprintln!("wong: could not keep an updated filter list: {error}");
            UpdateResult::NotKept {
                message: error.to_string(),
            }
        }
    }
}

/// The refusal for a request without a usable response.
fn refusal_for_request(failure: Failure, list: &FilterList) -> Refusal {
    match failure {
        Failure::TooLarge => Refusal::TooLarge {
            limit: size_cap(list) as u64,
        },
        Failure::Refused | Failure::NoAnswer | Failure::Cancelled => {
            Refusal::Download { status: None }
        }
    }
}

/// The address `list` is fetched from: always the one `catalog` names,
/// except that a debug build may be pointed at a local test server
/// ([`test_base_address`]). Release builds have no such switch.
pub fn request_address(list: &FilterList) -> String {
    #[cfg(debug_assertions)]
    if let Some(base) = test_base_address(std::env::args()) {
        return format!("{base}{}.txt", list.id);
    }
    list.address.to_string()
}

/// Debug builds only: the launch argument that sends every list request
/// to a local https test server instead
/// (`--wong-test-filter-list-base=https://127.0.0.1:8443/`).
#[cfg(debug_assertions)]
pub const TEST_BASE_ARGUMENT: &str = "--wong-test-filter-list-base=";

/// Debug builds only: the test server named at launch, if it is an
/// `https` address on this Mac (`127.0.0.1` or `localhost`), ending in
/// `/`. Anything else is ignored, so the switch can never send the
/// requests to another host.
#[cfg(debug_assertions)]
fn test_base_address(arguments: impl IntoIterator<Item = String>) -> Option<String> {
    let base = arguments.into_iter().find_map(|argument| {
        argument
            .strip_prefix(TEST_BASE_ARGUMENT)
            .map(str::to_string)
    })?;
    let rest = base.strip_prefix("https://")?;
    // The authority runs to the first `/`, `?` or `#`. User information
    // (`localhost:x@other.example`) would make another host the real
    // one, so any `@` is refused (security review L5).
    let authority = rest.split(['/', '?', '#']).next()?;
    if authority.contains('@') {
        return None;
    }
    let host = match authority.rsplit_once(':') {
        Some((host, port))
            if !port.is_empty() && port.bytes().all(|byte| byte.is_ascii_digit()) =>
        {
            host
        }
        Some(_) => return None,
        None => authority,
    };
    let local = matches!(host, "127.0.0.1" | "localhost");
    let plain = !base.contains(['?', '#']);
    (local && plain && base.ends_with('/')).then_some(base)
}

/// The lists `scope` covers. With every category off, "in use" means
/// none, so all lists are fetched instead. A category of wong's own rule
/// lists ("YouTube ads", ADR 0051) has no list to fetch and is skipped;
/// when it is the only kind on, "Update Lists" fetches nothing at all
/// (review L6) and Settings turns the button off
/// ([`update_lists_has_lists`]); only "Update All Lists" fetches every
/// list then.
fn lists_in(scope: Scope) -> Vec<&'static FilterList> {
    lists_for(scope, &settings::blocking_categories())
}

/// [`lists_in`] for the categories `enabled`.
fn lists_for(scope: Scope, enabled: &[Category]) -> Vec<&'static FilterList> {
    let categories = match scope {
        Scope::AllLists => Category::ALL.to_vec(),
        Scope::CategoriesInUse if enabled.is_empty() => Category::ALL.to_vec(),
        Scope::CategoriesInUse => enabled.to_vec(),
    };
    categories.into_iter().flat_map(Category::lists).collect()
}

/// Whether "Update Lists" has any list to fetch now: false when the only
/// categories on are wong's own ("YouTube ads"), which have no address.
pub fn update_lists_has_lists() -> bool {
    !lists_in(Scope::CategoriesInUse).is_empty()
}

/// Seconds since 1970.
fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |since| since.as_secs())
}

/// One update run, shared by the request and compile callbacks.
struct Run {
    store: ListStore,
    lists: Vec<&'static FilterList>,
    /// The next list to fetch.
    next: Cell<usize>,
    /// What came of each list so far.
    results: RefCell<BTreeMap<&'static str, UpdateResult>>,
    /// Copies that passed [`check_download`], waiting for their
    /// category's compile.
    candidates: RefCell<Vec<(&'static FilterList, Rc<str>)>>,
    /// Categories whose compile has not answered yet.
    compiles_pending: Cell<usize>,
    on_change: fn(),
}

/// Starts an update of the lists in `scope` unless one runs. `on_change`
/// runs when it starts and when it ends (Settings shows the progress).
pub fn start(scope: Scope, on_change: fn()) {
    if RUNNING.get() {
        return;
    }
    let lists = lists_in(scope);
    if lists.is_empty() {
        // Nothing to fetch (only wong's own categories are on): no
        // request, no "last check" recorded.
        return;
    }
    let Some(store) = ListStore::default_location() else {
        return;
    };
    RUNNING.set(true);
    CANCELLED.set(false);
    let run = Rc::new(Run {
        store,
        lists,
        next: Cell::new(0),
        results: RefCell::new(BTreeMap::new()),
        candidates: RefCell::new(Vec::new()),
        compiles_pending: Cell::new(0),
        on_change,
    });
    fetch_next(run);
    // After the first request started, so Settings can offer Cancel.
    if RUNNING.get() {
        on_change();
    }
}

/// Fetches the next list, one at a time; then tries the candidates.
fn fetch_next(run: Rc<Run>) {
    if CANCELLED.get() {
        finish_cancelled(&run);
        return;
    }
    let index = run.next.get();
    let Some(list) = run.lists.get(index).copied() else {
        try_candidates(run);
        return;
    };
    run.next.set(index + 1);
    // The system would send the interface languages; one fixed value
    // says nothing about this Mac (measured against the test server).
    let request = Request::get(request_address(list)).header("Accept-Language", "en");
    let answered = run.clone();
    let handle = own_requests::send_with_limit(request, size_cap(list), move |response| {
        DOWNLOAD.set(None);
        if CANCELLED.get() {
            finish_cancelled(&answered);
            return;
        }
        let outcome = match response {
            Err(failure) => Err(refusal_for_request(failure, list)),
            Ok(response) if !response.is_success() => Err(Refusal::Download {
                status: Some(response.status as i64),
            }),
            Ok(response) => {
                let current = super::current_text(list);
                check_download(list, current.as_str(), response.body)
            }
        };
        match outcome {
            Ok(Checked::Unchanged) => record(&answered, list, UpdateResult::UpToDate),
            Ok(Checked::Candidate(text)) => answered
                .candidates
                .borrow_mut()
                .push((list, Rc::from(text))),
            Err(reason) => record(&answered, list, UpdateResult::Refused { reason }),
        }
        fetch_next(answered.clone());
    });
    // Set after the call: a request refused at once has already ended
    // (and the next one may have started) by the time this line runs.
    if handle.is_some() && RUNNING.get() && run.next.get() == index + 1 {
        DOWNLOAD.set(handle);
    }
}

/// Ends a cancelled update: nothing was tried and nothing is recorded,
/// so the time of the last finished check stays.
fn finish_cancelled(run: &Run) {
    DOWNLOAD.set(None);
    RUNNING.set(false);
    (run.on_change)();
}

fn record(run: &Run, list: &'static FilterList, result: UpdateResult) {
    run.results.borrow_mut().insert(list.id, result);
}

/// Hands each category's new copies to the blocking code, which converts
/// and compiles them and makes them current only if WebKit compiled them.
fn try_candidates(run: Rc<Run>) {
    let candidates = std::mem::take(&mut *run.candidates.borrow_mut());
    let mut by_category: BTreeMap<Category, Vec<(&'static FilterList, Rc<str>)>> = BTreeMap::new();
    for (list, text) in candidates {
        by_category
            .entry(list.category)
            .or_default()
            .push((list, text));
    }
    if by_category.is_empty() {
        finish(&run);
        return;
    }
    run.compiles_pending.set(by_category.len());
    for (category, texts) in by_category {
        let tried = run.clone();
        let kept = texts.clone();
        super::try_texts(category, texts, move |outcome| {
            for (list, text) in kept {
                let result = match &outcome {
                    Ok(()) => kept_result(tried.store.replace(list, &text)),
                    Err(unavailable) => UpdateResult::Refused {
                        reason: refusal_for(unavailable),
                    },
                };
                record(&tried, list, result);
            }
            let pending = tried.compiles_pending.get() - 1;
            tried.compiles_pending.set(pending);
            if pending == 0 {
                finish(&tried);
            }
        });
    }
}

/// Saves what came of each list and the time of the check.
fn finish(run: &Run) {
    let mut state = run.store.state();
    let checked_at = now();
    state.last_check = Some(checked_at);
    for (id, result) in run.results.borrow().iter() {
        let entry = state.lists.entry((*id).to_string()).or_default();
        if *result == UpdateResult::Updated {
            entry.updated_at = Some(checked_at);
        }
        entry.last_result = Some(result.clone());
    }
    if let Err(error) = run.store.save_state(&state) {
        eprintln!("wong: could not save the filter list record: {error}");
    }
    RUNNING.set(false);
    (run.on_change)();
}

/// "Use Bundled Lists": removes every updated copy and goes back to the
/// bundled ones; categories in use are compiled again from them while
/// their current lists stay attached.
pub fn use_bundled_lists(on_change: fn()) {
    if RUNNING.get() {
        return;
    }
    if let Some(store) = ListStore::default_location()
        && let Err(error) = store.remove_all(&catalog::LISTS)
    {
        eprintln!("wong: could not remove the updated lists: {error}");
    }
    super::use_bundled_texts();
    on_change();
}

/// What Settings shows about one list.
pub struct ListFacts {
    /// The list the facts are about.
    pub list: &'static FilterList,
    /// The header of the copy in use.
    pub header: ListHeader,
    /// `Last modified` of the bundled copy.
    pub bundled_date: Option<String>,
    /// An updated copy is in use.
    pub updated: bool,
    /// How its last update ended.
    pub last_result: Option<UpdateResult>,
}

/// The facts of every list, and when the lists were last checked
/// (seconds since 1970).
pub fn facts() -> (Vec<ListFacts>, Option<u64>) {
    let state = ListStore::default_location()
        .map(|store| store.state())
        .unwrap_or_default();
    let facts = catalog::LISTS
        .iter()
        .map(|list| {
            let text = super::current_text(list);
            ListFacts {
                list,
                header: ListHeader::parse(text.as_str()),
                bundled_date: ListHeader::parse(list.bundled).last_modified,
                updated: matches!(text, ListText::Updated(_)),
                last_result: state
                    .lists
                    .get(list.id)
                    .and_then(|record| record.last_result.clone()),
            }
        })
        .collect();
    (facts, state.last_check)
}

/// Converts a category's texts the way an update would, so tests can
/// check the rule limit decides before WebKit is asked.
#[cfg(test)]
fn conversion_result(texts: &[&str], limit: usize) -> Result<usize, Refusal> {
    let rules = filter_converter::convert(texts);
    let mut count = 0;
    for kind in [rules.network, rules.cosmetic] {
        count += kind
            .into_webkit_lists(limit)
            .map_err(|too_many| refusal_for(&Unavailable::TooManyRules(too_many)))?
            .len();
    }
    Ok(count)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::services::content_blocking::list_store::tests::TemporaryFolder;

    fn easylist() -> &'static FilterList {
        catalog::list("easylist").unwrap()
    }

    /// "YouTube ads" has no list address (ADR 0051): Update Lists never
    /// fetches anything for it, and with only it on, the button fetches
    /// nothing (review L6); Update All Lists still fetches every list.
    #[test]
    fn update_lists_skips_youtube_ads() {
        let ids = |lists: Vec<&'static FilterList>| -> Vec<&'static str> {
            lists.into_iter().map(|list| list.id).collect()
        };
        assert_eq!(
            ids(lists_for(
                Scope::CategoriesInUse,
                &[Category::Ads, Category::YouTubeAds]
            )),
            vec!["easylist"]
        );
        let every = ids(lists_for(Scope::AllLists, &[]));
        assert_eq!(every.len(), catalog::LISTS.len());
        assert!(lists_for(Scope::CategoriesInUse, &[Category::YouTubeAds]).is_empty());
        assert_eq!(
            ids(lists_for(Scope::AllLists, &[Category::YouTubeAds])),
            every
        );
        assert_eq!(ids(lists_for(Scope::CategoriesInUse, &[])), every);
    }

    #[test]
    fn the_size_cap_is_three_times_the_bundled_copy_and_at_most_20_mb() {
        let list = easylist();
        assert_eq!(size_cap(list), list.bundled.len() * 3);
        let mut body = list.bundled.as_bytes().to_vec();
        body.resize(size_cap(list) + 1, b'\n');
        assert_eq!(
            check_download(list, "", body),
            Err(Refusal::TooLarge {
                limit: size_cap(list) as u64
            })
        );
        assert!(size_cap(list) <= SIZE_CEILING);
    }

    #[test]
    fn the_header_must_name_the_expected_list() {
        let list = easylist();
        for (body, title) in [
            ("<!doctype html><title>EasyList</title>", None),
            (
                "[Adblock Plus 2.0]\n! Title: EasyPrivacy\n||x.example^",
                Some("EasyPrivacy"),
            ),
            ("||x.example^\n! Title: EasyList", Some("EasyList")),
        ] {
            assert_eq!(
                check_download(list, "", body.as_bytes().to_vec()),
                Err(Refusal::WrongHeader {
                    title: title.map(str::to_string)
                }),
                "{body}"
            );
        }
        assert_eq!(
            check_download(list, "", vec![0xff, 0xfe, 0x00]),
            Err(Refusal::NotText)
        );
    }

    #[test]
    fn the_filter_count_must_stay_within_half_of_the_bundled_one() {
        let list = easylist();
        let bundled = catalog::filter_count(list.bundled);
        let header = "[Adblock Plus 2.0]\n! Title: EasyList\n";
        let with_filters = |count: usize| {
            let mut text = header.to_string();
            for index in 0..count {
                text.push_str(&format!("||ads{index}.example^\n"));
            }
            text.into_bytes()
        };
        assert_eq!(
            check_download(list, "", with_filters(bundled / 3)),
            Err(Refusal::FilterCount {
                found: (bundled / 3) as u64,
                bundled: bundled as u64
            })
        );
        assert!(matches!(
            check_download(list, "", with_filters(bundled * 2)),
            Err(Refusal::FilterCount { .. })
        ));
        assert!(filter_count_is_plausible(bundled / 2, bundled));
        assert!(filter_count_is_plausible(bundled * 3 / 2, bundled));
        assert!(matches!(
            check_download(list, "", with_filters(bundled)),
            Ok(Checked::Candidate(_))
        ));
    }

    /// Security review H1: an update must not bring a flood of
    /// exceptions that turn a category off on whole sites.
    #[test]
    fn a_copy_adding_many_whole_site_exceptions_is_refused() {
        let list = easylist();
        let with_exceptions = |count: usize| {
            let mut text = list.bundled.to_string();
            for index in 0..count {
                text.push_str(&format!("\n@@||site{index}.example^$document"));
            }
            text.into_bytes()
        };
        assert!(matches!(
            check_download(
                list,
                list.bundled,
                with_exceptions(MAXIMUM_NEW_WHOLE_SITE_EXCEPTIONS)
            ),
            Ok(Checked::Candidate(_))
        ));
        assert_eq!(
            check_download(
                list,
                list.bundled,
                with_exceptions(MAXIMUM_NEW_WHOLE_SITE_EXCEPTIONS + 1)
            ),
            Err(Refusal::WholeSiteExceptions {
                added: (MAXIMUM_NEW_WHOLE_SITE_EXCEPTIONS + 1) as u64
            })
        );
    }

    #[test]
    fn the_copy_in_use_is_reported_unchanged_and_a_bom_is_ignored() {
        let list = easylist();
        let mut body = "\u{feff}".as_bytes().to_vec();
        body.extend_from_slice(list.bundled.as_bytes());
        assert_eq!(
            check_download(list, list.bundled, body),
            Ok(Checked::Unchanged)
        );
    }

    #[test]
    fn a_category_too_long_for_the_limit_is_refused_before_webkit() {
        let mut text = String::from("[Adblock Plus 2.0]\n! Title: EasyList\n");
        for index in 0..30 {
            text.push_str(&format!("||ads{index}.example^\n"));
        }
        text.push_str("@@||ok.example^\n");
        // Room for the rules in two parts …
        assert_eq!(conversion_result(&[&text], 20), Ok(2));
        // … but not when the exceptions leave too little room per part.
        assert!(matches!(
            conversion_result(&[&text], 5),
            Err(Refusal::TooManyRules { .. })
        ));
    }

    /// A refused copy never touches the stored one: the last good copy
    /// stays, and so does the bundled one when there was none.
    #[test]
    fn a_refused_update_keeps_the_previous_copy() {
        let folder = TemporaryFolder::new("rollback");
        let store = ListStore::at(folder.0.clone());
        let list = easylist();
        let good = format!("{}\n||good.example^\n", list.bundled);
        store.replace(list, &good).unwrap();
        for body in [
            b"<html>".to_vec(),
            "[Adblock Plus 2.0]\n! Title: EasyList\n||one.example^\n"
                .as_bytes()
                .to_vec(),
        ] {
            let outcome = check_download(list, &good, body);
            assert!(outcome.is_err());
            assert_eq!(store.text(list).as_deref(), Some(good.as_str()));
        }
        // An accepted copy replaces it whole.
        let newer = format!("{}\n||newer.example^\n", list.bundled);
        let Ok(Checked::Candidate(text)) = check_download(list, &good, newer.clone().into_bytes())
        else {
            panic!("a plausible copy is a candidate");
        };
        store.replace(list, &text).unwrap();
        assert_eq!(store.text(list), Some(newer));
    }

    #[test]
    fn requests_go_to_the_fixed_address() {
        let list = easylist();
        assert_eq!(list.address, "https://easylist.to/easylist/easylist.txt");
        // The test binary is not started with the debug switch, so the
        // fixed address is used.
        assert_eq!(request_address(list), list.address);
    }

    /// The debug-only switch can point the requests at a local https
    /// server, never at another host.
    #[cfg(debug_assertions)]
    #[test]
    fn the_test_server_switch_takes_local_https_only() {
        let base = |argument: &str| test_base_address([argument.to_string()]);
        assert_eq!(
            base("--wong-test-filter-list-base=https://127.0.0.1:8443/").as_deref(),
            Some("https://127.0.0.1:8443/")
        );
        assert_eq!(
            base("--wong-test-filter-list-base=https://localhost/lists/").as_deref(),
            Some("https://localhost/lists/")
        );
        for refused in [
            "--wong-test-filter-list-base=https://easylist.example/",
            "--wong-test-filter-list-base=http://127.0.0.1:8443/",
            "--wong-test-filter-list-base=https://127.0.0.1.example/",
            "--wong-test-filter-list-base=https://127.0.0.1:8443",
            "--wong-test-filter-list-base=https://localhost:x@easylist.example/",
            "--wong-test-filter-list-base=https://127.0.0.1@easylist.example/",
            "--wong-test-filter-list-base=https://127.0.0.1:8443@easylist.example/",
            "--wong-test-filter-list-base=https://127.0.0.1:/",
            "--wong-test-filter-list-base=https://localhost:8443/?x=/",
            "--wong-test-filter-list-base=https://[::1]:8443/",
            "https://127.0.0.1:8443/",
        ] {
            assert_eq!(base(refused), None, "{refused}");
        }
    }

    #[test]
    fn a_copy_that_cannot_be_written_is_not_reported_as_updated() {
        assert_eq!(kept_result(Ok(())), UpdateResult::Updated);
        let failed = kept_result(Err(std::io::Error::other("disk full")));
        assert_eq!(
            failed,
            UpdateResult::NotKept {
                message: "disk full".into()
            }
        );
    }

    #[test]
    fn refusals_name_the_check_that_failed() {
        let list = easylist();
        assert_eq!(
            refusal_for_request(Failure::TooLarge, list),
            Refusal::TooLarge {
                limit: size_cap(list) as u64
            }
        );
        assert_eq!(
            refusal_for_request(Failure::NoAnswer, list),
            Refusal::Download { status: None }
        );
        assert_eq!(
            refusal_for_request(Failure::Cancelled, list),
            Refusal::Download { status: None }
        );
        // Nothing to cancel while no update runs.
        assert!(!can_cancel());
        cancel();
        assert!(!is_running());
        assert_eq!(
            refusal_for(&Unavailable::Compile("bad".into())),
            Refusal::Compile {
                message: "bad".into()
            }
        );
    }
}
